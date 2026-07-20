import { polygonHull } from "d3-polygon";
import { line, curveCatmullRomClosed } from "d3-shape";

export interface Point {
  x: number;
  y: number;
}

const HULL_PAD = 24;

const pathLine = line<Point>()
  .x((p) => p.x)
  .y((p) => p.y)
  .curve(curveCatmullRomClosed.alpha(0.5));

/**
 * Build an SVG path for a domain's hull. Handles degenerate cases:
 * - 0 points: empty string
 * - 1 point: circle of radius HULL_PAD around the point
 * - 2 points: stadium (rectangle with semicircular ends) between them
 * - 3+ points: convex hull, expanded HULL_PAD outward, smoothed with
 *   closed Catmull-Rom Bezier
 */
export function hullPathForDomain(points: ReadonlyArray<Point>): string {
  if (points.length === 0) return "";
  if (points.length === 1) {
    const { x, y } = points[0];
    const r = HULL_PAD;
    // SVG circle as a closed path
    return `M ${x - r} ${y} A ${r} ${r} 0 1 0 ${x + r} ${y} A ${r} ${r} 0 1 0 ${x - r} ${y} Z`;
  }
  if (points.length === 2) {
    const [a, b] = points;
    // Stadium: vector perpendicular to ab, length HULL_PAD
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const len = Math.hypot(dx, dy) || 1;
    const nx = (-dy / len) * HULL_PAD;
    const ny = (dx / len) * HULL_PAD;
    // Two arcs joining the four offset corners
    const a1 = { x: a.x + nx, y: a.y + ny };
    const a2 = { x: a.x - nx, y: a.y - ny };
    const b1 = { x: b.x + nx, y: b.y + ny };
    const b2 = { x: b.x - nx, y: b.y - ny };
    return (
      `M ${a1.x} ${a1.y} L ${b1.x} ${b1.y} ` +
      `A ${HULL_PAD} ${HULL_PAD} 0 0 1 ${b2.x} ${b2.y} ` +
      `L ${a2.x} ${a2.y} ` +
      `A ${HULL_PAD} ${HULL_PAD} 0 0 1 ${a1.x} ${a1.y} Z`
    );
  }
  const tuples: Array<[number, number]> = points.map((p) => [p.x, p.y]);
  const hull = polygonHull(tuples);
  if (!hull) return "";
  const c = hullCentroidFromTuples(hull);
  const expanded: Point[] = hull.map(([x, y]) => {
    const dx = x - c.x;
    const dy = y - c.y;
    const len = Math.hypot(dx, dy) || 1;
    return { x: x + (dx / len) * HULL_PAD, y: y + (dy / len) * HULL_PAD };
  });
  return (pathLine(expanded) ?? "") + " Z";
}

export function hullCentroid(points: ReadonlyArray<Point>): Point {
  if (points.length === 0) return { x: 0, y: 0 };
  let sx = 0;
  let sy = 0;
  for (const p of points) {
    sx += p.x;
    sy += p.y;
  }
  return { x: sx / points.length, y: sy / points.length };
}

function hullCentroidFromTuples(pts: ReadonlyArray<[number, number]>): Point {
  let sx = 0;
  let sy = 0;
  for (const [x, y] of pts) {
    sx += x;
    sy += y;
  }
  return { x: sx / pts.length, y: sy / pts.length };
}

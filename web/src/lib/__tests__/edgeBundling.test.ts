import { describe, test, expect } from "vitest";
import {
  computeStalkAnchors,
  bundledEdgePath,
  straightBowPath,
  BUNDLING_BASE,
  BUNDLING_K,
  BUNDLING_MAX,
} from "../edgeBundling";
import type { CompositeEdge } from "../collapseEdges";
import type { EdgeKind } from "@/domain";

const KIND: ReadonlySet<EdgeKind> = new Set<EdgeKind>(["DependsOn"]);

function edge(from: string, to: string): CompositeEdge {
  return { from, to, kinds: KIND, weight: 1 };
}

describe("computeStalkAnchors", () => {
  test("returns empty map when there are no edges", () => {
    const anchors = computeStalkAnchors(new Map(), []);
    expect(anchors.size).toBe(0);
  });

  test("places anchor in the direction of a single target", () => {
    const pos = new Map([
      ["s", { x: 0,   y: 0 }],
      ["t", { x: 500, y: 0 }],
    ]);
    const anchors = computeStalkAnchors(pos, [edge("s", "t")]);
    const a = anchors.get("s");
    expect(a).not.toBeNull();
    expect(a).toBeDefined();
    // outDeg=1 → BASE + K = 48, but clamped up to MIN=50
    const expectedLen = Math.max(BUNDLING_BASE + BUNDLING_K * 1, 50);
    expect(a!.x).toBeCloseTo(expectedLen, 5);
    expect(a!.y).toBeCloseTo(0, 5);
  });

  test("places anchor toward the centroid of coherent multi-target outgoing edges", () => {
    // Five targets all in the NE quadrant — coherent direction.
    const pos = new Map([
      ["s",  { x: 0,   y: 0   }],
      ["t1", { x: 400, y: 0   }],
      ["t2", { x: 400, y: 200 }],
      ["t3", { x: 400, y: 400 }],
      ["t4", { x: 200, y: 400 }],
      ["t5", { x: 0,   y: 400 }],
    ]);
    const anchors = computeStalkAnchors(pos, [
      edge("s", "t1"), edge("s", "t2"), edge("s", "t3"),
      edge("s", "t4"), edge("s", "t5"),
    ]);
    const a = anchors.get("s");
    expect(a).not.toBeNull();
    expect(a).toBeDefined();
    // len = clamp(BASE + 5K, MIN, MAX) = clamp(40 + 40, 50, 140) = 80
    const expectedLen = BUNDLING_BASE + BUNDLING_K * 5;
    expect(Math.hypot(a!.x, a!.y)).toBeCloseTo(expectedLen, 5);
    expect(a!.x).toBeGreaterThan(0);
    expect(a!.y).toBeGreaterThan(0);
  });

  test("returns null entry when outgoing targets span more than a half-plane", () => {
    // Four targets at the compass points — max gap is only 90°, well under 180°.
    const pos = new Map([
      ["s", { x: 0,    y: 0    }],
      ["n", { x: 0,    y: 100  }],
      ["e", { x: 100,  y: 0    }],
      ["s2",{ x: 0,    y: -100 }],
      ["w", { x: -100, y: 0    }],
    ]);
    const anchors = computeStalkAnchors(pos, [
      edge("s", "n"), edge("s", "e"), edge("s", "s2"), edge("s", "w"),
    ]);
    expect(anchors.has("s")).toBe(true);
    expect(anchors.get("s")).toBeNull();
  });

  test("caps stalk length at MAX for high out-degree", () => {
    // 20 targets all due east — coherent, but K*20 = 160 would exceed MAX=140.
    const pos = new Map<string, { x: number; y: number }>([["s", { x: 0, y: 0 }]]);
    const edges: CompositeEdge[] = [];
    for (let i = 0; i < 20; i++) {
      const id = `t${i}`;
      pos.set(id, { x: 500, y: i * 10 - 95 });
      edges.push(edge("s", id));
    }
    const a = computeStalkAnchors(pos, edges).get("s");
    expect(a).not.toBeNull();
    expect(Math.hypot(a!.x, a!.y)).toBeCloseTo(BUNDLING_MAX, 5);
  });

  test("does not include source nodes that have only incoming edges", () => {
    const pos = new Map([
      ["a", { x: 0,   y: 0 }],
      ["b", { x: 100, y: 0 }],
    ]);
    // Only an a→b edge; "b" has no outgoing.
    const anchors = computeStalkAnchors(pos, [edge("a", "b")]);
    expect(anchors.has("a")).toBe(true);
    expect(anchors.has("b")).toBe(false);
  });

  test("skips sources whose position is unknown", () => {
    const pos = new Map([["t", { x: 100, y: 0 }]]);  // no "s"
    const anchors = computeStalkAnchors(pos, [edge("s", "t")]);
    expect(anchors.has("s")).toBe(false);
  });

  test("ignores individual targets whose position is unknown when computing the centroid", () => {
    const pos = new Map([
      ["s",  { x: 0, y: 0 }],
      ["t1", { x: 100, y: 0 }],
      // t2 has no position — should be ignored, not crash, not pull centroid.
    ]);
    const anchors = computeStalkAnchors(pos, [edge("s", "t1"), edge("s", "t2")]);
    const a = anchors.get("s");
    expect(a).not.toBeNull();
    expect(a).toBeDefined();
    // With one known target due east, anchor sits on the +x axis.
    expect(a!.x).toBeGreaterThan(0);
    expect(a!.y).toBeCloseTo(0, 5);
  });

  test("returns no entry for sources where every outgoing target position is unknown", () => {
    const pos = new Map([["s", { x: 0, y: 0 }]]);
    const anchors = computeStalkAnchors(pos, [edge("s", "t1"), edge("s", "t2")]);
    expect(anchors.has("s")).toBe(false);
  });
});

describe("bundledEdgePath", () => {
  test("emits straight-line trunk to the anchor followed by a quadratic splay to the target", () => {
    // Source at origin, target due east at 1000, anchor at (60,0) along the same axis.
    // Quadratic control on the splay leg = T + SPLAY_PULL·(A − T)
    //                                    = (1000,0) + 0.45·(−940,0) = (577,0)
    const d = bundledEdgePath({ x: 0, y: 0 }, { x: 1000, y: 0 }, { x: 60, y: 0 });
    expect(d).toBe("M 0 0 L 60 0 Q 577 0 1000 0");
  });

  test("splay control point is pulled toward the anchor on both axes for a diagonal edge", () => {
    // A = (50,50), T = (1000,500). control = (1000,500) + 0.45·(−950,−450) = (572.5,297.5)
    const d = bundledEdgePath({ x: 0, y: 0 }, { x: 1000, y: 500 }, { x: 50, y: 50 });
    expect(d).toBe("M 0 0 L 50 50 Q 572.5 297.5 1000 500");
  });
});

describe("straightBowPath", () => {
  test("emits a quadratic Bézier matching the legacy outward-bow geometry", () => {
    // Reproduces the math from the old XRaySvgCanvas.computeBow helper:
    //   mx,my = midpoint; len = |midpoint|; dist = |b−a|;
    //   scale = min(dist,90) * 0.07; cx = mx + (mx/len)*scale; cy = my + (my/len)*scale.
    // a = (0,0), b = (100,0): mx=50, my=0, len=50, dist=100, scale=90*0.07=6.3
    // (mx/len)*scale = 6.3, (my/len)*scale = 0  → cx=56.3, cy=0
    const d = straightBowPath({ x: 0, y: 0 }, { x: 100, y: 0 });
    expect(d).toBe("M 0 0 Q 56.3 0 100 0");
  });
});

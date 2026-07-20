import { describe, test, expect } from "vitest";
import { collapseEdges } from "../collapseEdges";
import type { EdgeKind } from "@/domain";

const ALL: ReadonlySet<EdgeKind> = new Set([
  "DependsOn", "Cites", "Extends", "References", "Targets", "attaches", "Connects",
]);

describe("collapseEdges", () => {
  test("collapses two kinds between the same ordered pair into one composite", () => {
    const out = collapseEdges([
      { from: "a", to: "b", kind: "DependsOn" },
      { from: "a", to: "b", kind: "Cites" },
    ], ALL);
    expect(out).toHaveLength(1);
    expect(out[0].from).toBe("a");
    expect(out[0].to).toBe("b");
    expect([...out[0].kinds].sort()).toEqual(["Cites", "DependsOn"]);
    // Cites=1.0, DependsOn=0.8
    expect(out[0].weight).toBeCloseTo(1.8, 5);
  });

  test("preserves direction (a→b and b→a are separate composites)", () => {
    const out = collapseEdges([
      { from: "a", to: "b", kind: "DependsOn" },
      { from: "b", to: "a", kind: "Cites" },
    ], ALL);
    expect(out).toHaveLength(2);
  });

  test("filters out kinds not in active set before collapsing", () => {
    const out = collapseEdges([
      { from: "a", to: "b", kind: "DependsOn" },
      { from: "a", to: "b", kind: "Cites" },
    ], new Set<EdgeKind>(["DependsOn"]));
    expect(out).toHaveLength(1);
    expect(out[0].kinds.has("Cites")).toBe(false);
    expect(out[0].weight).toBeCloseTo(0.8, 5);
  });

  test("drops pairs whose entire kind set is filtered out", () => {
    const out = collapseEdges([
      { from: "a", to: "b", kind: "Cites" },
    ], new Set<EdgeKind>(["DependsOn"]));
    expect(out).toEqual([]);
  });

  test("returns empty array for empty input", () => {
    expect(collapseEdges([], ALL)).toEqual([]);
  });

  test("preserves total weight across all pairs (invariant for PageRank parity)", () => {
    const edges = [
      { from: "a", to: "b", kind: "DependsOn" as EdgeKind },
      { from: "a", to: "b", kind: "Cites"     as EdgeKind },
      { from: "b", to: "c", kind: "Extends"   as EdgeKind },
    ];
    const out = collapseEdges(edges, ALL);
    const totalCollapsed = out.reduce((s, e) => s + e.weight, 0);
    // 0.8 + 1.0 + 0.7 = 2.5
    expect(totalCollapsed).toBeCloseTo(2.5, 5);
  });
});

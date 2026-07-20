import { describe, test, expect } from "vitest";
import { computeTiers, edgeTier } from "../tiers";

describe("computeTiers", () => {
  test("assigns tier 5 to the top 7% and tier 1 to the bottom 35%", () => {
    const scores = new Map<string, number>();
    for (let i = 0; i < 100; i++) scores.set(`n${i}`, i);
    const tiers = computeTiers(scores);
    // node99 is in top 7%, must be tier 5
    expect(tiers.get("n99")).toBe(5);
    // node0 in bottom 35%, must be tier 1
    expect(tiers.get("n0")).toBe(1);
    // monotonic
    let prev = 0;
    for (let i = 0; i < 100; i++) {
      const t = tiers.get(`n${i}`)!;
      expect(t).toBeGreaterThanOrEqual(prev);
      prev = t;
    }
  });

  test("handles small populations (e.g. 5 nodes)", () => {
    const scores = new Map([["a", 1], ["b", 2], ["c", 3], ["d", 4], ["e", 5]]);
    const tiers = computeTiers(scores);
    expect(tiers.size).toBe(5);
    // every tier in [1,5]
    for (const t of tiers.values()) {
      expect(t).toBeGreaterThanOrEqual(1);
      expect(t).toBeLessThanOrEqual(5);
    }
    // top scorer is tier 5
    expect(tiers.get("e")).toBe(5);
  });

  test("returns empty for empty input", () => {
    expect(computeTiers(new Map()).size).toBe(0);
  });
});

describe("edgeTier", () => {
  test("averages endpoint tiers, ceiling", () => {
    expect(edgeTier(1, 1)).toBe(1);
    expect(edgeTier(1, 2)).toBe(2); // ceil(1.5) = 2
    expect(edgeTier(5, 5)).toBe(5);
    expect(edgeTier(2, 4)).toBe(3);
    expect(edgeTier(3, 4)).toBe(4); // ceil(3.5) = 4
  });
});
